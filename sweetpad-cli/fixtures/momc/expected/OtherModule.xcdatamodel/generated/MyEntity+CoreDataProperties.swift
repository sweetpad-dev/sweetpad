//
//  MyEntity+CoreDataProperties.swift
//  
//
//  Created by $(AUTHOR) on $(DATE).
//
//  This file was automatically generated and should not be edited.
//

public import Foundation
public import CoreData
import Other

public typealias MyEntityCoreDataPropertiesSet = NSSet

extension MyEntity {

    @nonobjc public class func fetchRequest() -> NSFetchRequest<MyEntity> {
        return NSFetchRequest<MyEntity>(entityName: "Entity")
    }

    @NSManaged nonisolated public var count: Int64
    @NSManaged nonisolated public var children: NSSet?

}

// MARK: Generated accessors for children
extension MyEntity {

    @objc(addChildrenObject:)
    @NSManaged nonisolated public func addToChildren(_ value: MyChild)

    @objc(removeChildrenObject:)
    @NSManaged nonisolated public func removeFromChildren(_ value: MyChild)

    @objc(addChildren:)
    @NSManaged nonisolated public func addToChildren(_ values: NSSet)

    @objc(removeChildren:)
    @NSManaged nonisolated public func removeFromChildren(_ values: NSSet)

}

extension MyEntity : Identifiable {

}
