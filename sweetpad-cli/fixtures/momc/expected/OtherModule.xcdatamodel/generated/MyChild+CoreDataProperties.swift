//
//  MyChild+CoreDataProperties.swift
//  
//
//  Created by $(AUTHOR) on $(DATE).
//
//  This file was automatically generated and should not be edited.
//

public import Foundation
public import CoreData
import Other

public typealias MyChildCoreDataPropertiesSet = NSSet

extension MyChild {

    @nonobjc public class func fetchRequest() -> NSFetchRequest<MyChild> {
        return NSFetchRequest<MyChild>(entityName: "Child")
    }

    @NSManaged nonisolated public var owner: MyEntity?

}
